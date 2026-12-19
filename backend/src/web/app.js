(function() {
    'use strict';

    const API_BASE = '';
    const STORAGE_KEYS = {
        DEVICE_ID: 'cortexa_device_id',
        USER_TOKEN: 'cortexa_user_token',
        USER_DATA: 'cortexa_user_data',
        GUEST_TOKEN: 'cortexa_guest_token',
        GUEST_DATA: 'cortexa_guest_data',
        GUEST_CONVERSATIONS: 'cortexa_guest_conversations',
        THEME: 'cortexa_theme',
        SIDEBAR_OPEN: 'cortexa_sidebar_open',
        SIDEBAR_COLLAPSED: 'cortexa_sidebar_collapsed',
        DRAFT: 'cortexa_draft_',
        ACTIVE_CONVERSATION: 'cortexa_active_conversation',
    };

    let state = {
        user: null,
        guest: null,
        conversations: [],
        activeConversationId: null,
        messages: [],
        isLoading: false,
        isSending: false,
        attachment: null,
        draft: '',
        theme: 'dark',
        sidebarOpen: false,
        sidebarCollapsed: false,
        deviceId: null,
    };

    const elements = {};

    function initElements() {
        elements.app = document.querySelector('.app');
        elements.sidebar = document.getElementById('sidebar');
        elements.sidebarToggle = document.getElementById('sidebarToggle');
        elements.newChatBtn = document.getElementById('newChatBtn');
        elements.conversationSearch = document.getElementById('conversationSearch');
        elements.conversationList = document.getElementById('conversationList');
        elements.pinnedGroup = document.getElementById('pinnedGroup');
        elements.todayGroup = document.getElementById('todayGroup');
        elements.weekGroup = document.getElementById('weekGroup');
        elements.monthGroup = document.getElementById('monthGroup');
        elements.olderGroup = document.getElementById('olderGroup');
        elements.accountBtn = document.getElementById('accountBtn');
        elements.accountMenu = document.getElementById('accountMenu');
        elements.accountAvatar = document.getElementById('accountAvatar');
        elements.accountName = document.getElementById('accountName');
        elements.signInBtn = document.getElementById('signInBtn');
        elements.settingsBtn = document.getElementById('settingsBtn');
        elements.upgradeBtn = document.getElementById('upgradeBtn');
        elements.signOutBtn = document.getElementById('signOutBtn');
        elements.emptyState = document.getElementById('emptyState');
        elements.greeting = document.getElementById('greeting');
        elements.chatArea = document.getElementById('chatArea');
        elements.messages = document.getElementById('messages');
        elements.composer = document.getElementById('composer');
        elements.messageInput = document.getElementById('messageInput');
        elements.sendBtn = document.getElementById('sendBtn');
        elements.attachBtn = document.getElementById('attachBtn');
        elements.attachmentPreview = document.getElementById('attachmentPreview');
        elements.attachmentName = document.getElementById('attachmentName');
        elements.attachmentRemove = document.getElementById('attachmentRemove');
        elements.toastContainer = document.getElementById('toastContainer');
        elements.authModal = document.getElementById('authModal');
        elements.authClose = document.getElementById('authClose');
        elements.authForm = document.getElementById('authForm');
        elements.authTitle = document.getElementById('authTitle');
        elements.authSubtitle = document.getElementById('authSubtitle');
        elements.authEmail = document.getElementById('authEmail');
        elements.authUsername = document.getElementById('authUsername');
        elements.authPassword = document.getElementById('authPassword');
        elements.authConfirm = document.getElementById('authConfirm');
        elements.authSubmit = document.getElementById('authSubmit');
        elements.authSwitch = document.getElementById('authSwitch');
        elements.switchMode = document.getElementById('switchMode');
        elements.switchText = document.getElementById('switchText');
        elements.settingsModal = document.getElementById('settingsModal');
        elements.settingsClose = document.getElementById('settingsClose');
        elements.tabBtns = document.querySelectorAll('.tab-btn');
        elements.tabPanels = document.querySelectorAll('.tab-panel');
        elements.profileForm = document.getElementById('profileForm');
        elements.passwordForm = document.getElementById('passwordForm');
        elements.deleteForm = document.getElementById('deleteForm');
        elements.themeSelect = document.getElementById('themeSelect');
        elements.renameModal = document.getElementById('renameModal');
        elements.renameForm = document.getElementById('renameForm');
        elements.renameInput = document.getElementById('renameInput');
        elements.renameCancel = document.getElementById('renameCancel');
        elements.deleteConfirmModal = document.getElementById('deleteConfirmModal');
        elements.deleteConvCancel = document.getElementById('deleteConvCancel');
        elements.deleteConvConfirm = document.getElementById('deleteConvConfirm');
    }

    function generateDeviceId() {
        let deviceId = localStorage.getItem(STORAGE_KEYS.DEVICE_ID);
        if (!deviceId) {
            deviceId = 'dev_' + crypto.randomUUID().replace(/-/g, '');
            localStorage.setItem(STORAGE_KEYS.DEVICE_ID, deviceId);
        }
        return deviceId;
    }

    function getTheme() {
        const saved = localStorage.getItem(STORAGE_KEYS.THEME);
        if (saved) return saved;
        return window.matchMedia('(prefers-color-scheme: dark)').matches ? 'dark' : 'light';
    }

    function applyTheme(theme) {
        document.documentElement.setAttribute('data-theme', theme);
        state.theme = theme;
        localStorage.setItem(STORAGE_KEYS.THEME, theme);
    }

    function loadSidebarState() {
        const open = localStorage.getItem(STORAGE_KEYS.SIDEBAR_OPEN) === 'true';
        const collapsed = localStorage.getItem(STORAGE_KEYS.SIDEBAR_COLLAPSED) === 'true';
        state.sidebarOpen = open;
        state.sidebarCollapsed = collapsed;
        if (open) elements.sidebar.classList.add('open');
        if (collapsed) elements.sidebar.classList.add('collapsed');
    }

    function saveSidebarState() {
        localStorage.setItem(STORAGE_KEYS.SIDEBAR_OPEN, state.sidebarOpen);
        localStorage.setItem(STORAGE_KEYS.SIDEBAR_COLLAPSED, state.sidebarCollapsed);
    }

    async function apiRequest(path, options = {}) {
        const headers = { 'Content-Type': 'application/json', ...options.headers };
        const token = state.user?.token || state.guest?.token;
        if (token) headers['Authorization'] = `Bearer ${token}`;

        const config = { ...options, headers };
        if (options.body && !(options.body instanceof FormData)) {
            config.body = JSON.stringify(options.body);
        } else if (options.body instanceof FormData) {
            delete headers['Content-Type'];
        }

        const response = await fetch(`${API_BASE}${path}`, config);
        const data = await response.json().catch(() => ({}));

        if (!response.ok) {
            const error = new Error(data.error || `HTTP ${response.status}`);
            error.status = response.status;
            error.data = data;
            throw error;
        }
        return data;
    }

    async function initGuest() {
        const savedGuest = localStorage.getItem(STORAGE_KEYS.GUEST_TOKEN);
        const savedGuestData = localStorage.getItem(STORAGE_KEYS.GUEST_DATA);
        const savedConversations = localStorage.getItem(STORAGE_KEYS.GUEST_CONVERSATIONS);

        if (savedGuest && savedGuestData) {
            try {
                state.guest = { token: savedGuest, ...JSON.parse(savedGuestData) };
                state.conversations = JSON.parse(savedConversations || '[]');
                return;
            } catch {}
        }

        const deviceId = generateDeviceId();
        const data = await apiRequest('/api/guest/session', {
            method: 'POST',
            body: { device_id: deviceId }
        });
        state.guest = { token: data.token, guest_id: data.guest_id, device_id: deviceId };
        state.conversations = [];
        saveGuestState();
    }

    function saveGuestState() {
        if (state.guest) {
            localStorage.setItem(STORAGE_KEYS.GUEST_TOKEN, state.guest.token);
            localStorage.setItem(STORAGE_KEYS.GUEST_DATA, JSON.stringify({
                guest_id: state.guest.guest_id,
                device_id: state.guest.device_id
            }));
            localStorage.setItem(STORAGE_KEYS.GUEST_CONVERSATIONS, JSON.stringify(state.conversations));
        }
    }

    function clearGuestState() {
        localStorage.removeItem(STORAGE_KEYS.GUEST_TOKEN);
        localStorage.removeItem(STORAGE_KEYS.GUEST_DATA);
        localStorage.removeItem(STORAGE_KEYS.GUEST_CONVERSATIONS);
        state.guest = null;
        state.conversations = [];
    }

    function saveUserState() {
        if (state.user) {
            localStorage.setItem(STORAGE_KEYS.USER_TOKEN, state.user.token);
            localStorage.setItem(STORAGE_KEYS.USER_DATA, JSON.stringify({
                user_id: state.user.user_id,
                username: state.user.username,
                is_premium: state.user.is_premium
            }));
        }
    }

    function clearUserState() {
        localStorage.removeItem(STORAGE_KEYS.USER_TOKEN);
        localStorage.removeItem(STORAGE_KEYS.USER_DATA);
        state.user = null;
    }

    function loadUserState() {
        const token = localStorage.getItem(STORAGE_KEYS.USER_TOKEN);
        const data = localStorage.getItem(STORAGE_KEYS.USER_DATA);
        if (token && data) {
            try {
                state.user = { token, ...JSON.parse(data) };
            } catch {
                clearUserState();
            }
        }
    }

    function updateAuthUI() {
        const isAuth = !!state.user;
        elements.signInBtn.hidden = isAuth;
        elements.settingsBtn.hidden = !isAuth;
        elements.upgradeBtn.hidden = !isAuth;
        elements.signOutBtn.hidden = !isAuth;
        elements.attachBtn.disabled = !isAuth;

        if (isAuth) {
            elements.accountName.textContent = state.user.username;
            elements.accountAvatar.textContent = state.user.username.charAt(0).toUpperCase();
        } else {
            elements.accountName.textContent = 'Guest';
            elements.accountAvatar.textContent = 'G';
        }
    }

    function setGreeting() {
        const name = state.user?.username || 'Guest';
        const hour = new Date().getHours();
        let greeting = 'Good morning';
        if (hour >= 12 && hour < 17) greeting = 'Good afternoon';
        else if (hour >= 17) greeting = 'Good evening';
        elements.greeting.textContent = `${greeting}, ${name}`;
    }

    function formatDate(date) {
        const d = new Date(date);
        const now = new Date();
        const today = new Date(now.getFullYear(), now.getMonth(), now.getDate());
        const msgDate = new Date(d.getFullYear(), d.getMonth(), d.getDate());

        if (msgDate.getTime() === today.getTime()) {
            return d.toLocaleTimeString([], { hour: '2-digit', minute: '2-digit' });
        }
        const diff = Math.floor((today - msgDate) / (1000 * 60 * 60 * 24));
        if (diff === 1) return 'Yesterday';
        if (diff < 7) return d.toLocaleDateString([], { weekday: 'short' });
        if (diff < 30) return d.toLocaleDateString([], { month: 'short', day: 'numeric' });
        return d.toLocaleDateString([], { month: 'short', day: 'numeric', year: '2-digit' });
    }

    function groupConversations(conversations) {
        const now = new Date();
        const today = new Date(now.getFullYear(), now.getMonth(), now.getDate());
        const weekAgo = new Date(today.getTime() - 7 * 24 * 60 * 60 * 1000);
        const monthAgo = new Date(today.getTime() - 30 * 24 * 60 * 60 * 1000);

        const groups = { pinned: [], today: [], week: [], month: [], older: [] };

        for (const conv of conversations) {
            const updated = new Date(conv.updated_at);
            if (conv.is_pinned) {
                groups.pinned.push(conv);
            } else if (updated >= today) {
                groups.today.push(conv);
            } else if (updated >= weekAgo) {
                groups.week.push(conv);
            } else if (updated >= monthAgo) {
                groups.month.push(conv);
            } else {
                groups.older.push(conv);
            }
        }
        return groups;
    }

    function renderConversations() {
        const groups = groupConversations(state.conversations);
        const searchTerm = elements.conversationSearch.value.toLowerCase();

        const groupElements = {
            pinned: elements.pinnedGroup.querySelector('.conversation-items'),
            today: elements.todayGroup.querySelector('.conversation-items'),
            week: elements.weekGroup.querySelector('.conversation-items'),
            month: elements.monthGroup.querySelector('.conversation-items'),
            older: elements.olderGroup.querySelector('.conversation-items'),
        };

        for (const [key, list] of Object.entries(groupElements)) {
            list.innerHTML = '';
            const convs = groups[key].filter(c =>
                c.title.toLowerCase().includes(searchTerm)
            );
            if (convs.length === 0) {
                if (searchTerm) {
                    list.parentElement.hidden = true;
                } else {
                    list.parentElement.hidden = key !== 'pinned' && key !== 'today';
                }
                continue;
            }
            list.parentElement.hidden = false;
            for (const conv of convs) {
                const li = document.createElement('li');
                li.className = `conversation-item${conv.is_pinned ? ' pinned' : ''}${conv.id === state.activeConversationId ? ' active' : ''}`;
                li.dataset.id = conv.id;
                li.setAttribute('role', 'listitem');
                li.setAttribute('tabindex', '0');
                li.innerHTML = `
                    ${conv.is_pinned ? '<svg class="icon pin-indicator" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><path d="M12 17v5M9 12l3-3 3 3M4 12h16"/></svg>' : ''}
                    <div class="conversation-content">
                        <span class="conversation-title">${escapeHtml(conv.title)}</span>
                        <span class="conversation-meta">${formatDate(conv.updated_at)}</span>
                    </div>
                    <div class="conversation-actions">
                        <button class="action-btn rename-btn" aria-label="Rename" title="Rename"><svg class="icon" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><path d="M11 4H4a2 2 0 0 0-2 2v14a2 2 0 0 0 2 2h14a2 2 0 0 0 2-2v-7"/><path d="M18.5 2.5a2.121 2.121 0 0 1 3 3L12 15l-4 1 1-4 9.5-9.5z"/></svg></button>
                        <button class="action-btn pin-btn" aria-label="${conv.is_pinned ? 'Unpin' : 'Pin'}" title="${conv.is_pinned ? 'Unpin' : 'Pin'}"><svg class="icon" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><path d="M12 17v5M9 12l3-3 3 3M4 12h16"/></svg></button>
                        <button class="action-btn delete-btn" aria-label="Delete" title="Delete"><svg class="icon" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><path d="M3 6h18M19 6v14a2 2 0 0 1-2 2H7a2 2 0 0 1-2-2V6m3 0V4a2 2 0 0 1 2-2h4a2 2 0 0 1 2 2v2"/></svg></button>
                    </div>
                `;
                list.appendChild(li);
            }
        }
    }

    function escapeHtml(text) {
        const div = document.createElement('div');
        div.textContent = text;
        return div.innerHTML;
    }

    function createMessageElement(msg, isPending = false) {
        const div = document.createElement('div');
        div.className = `message ${msg.role}${isPending ? ' pending' : ''}`;
        div.dataset.id = msg.id || crypto.randomUUID();

        const time = msg.created_at ? formatDate(msg.created_at) : '';
        const avatarChar = msg.role === 'assistant' ? 'C' : (state.user?.username?.charAt(0).toUpperCase() || 'U');

        let content = `<div class="message-avatar">${avatarChar}</div><div class="message-content"><div class="message-bubble">${escapeHtml(msg.content)}</div>`;
        if (msg.attachment_name) {
            content += `<div class="message-attachment"><img src="${escapeHtml(msg.attachment_url || '')}" alt="${escapeHtml(msg.attachment_name)}" loading="lazy"></div>`;
        }
        if (time) content += `<span class="message-time">${time}</span>`;
        content += '</div>';
        div.innerHTML = content;
        return div;
    }

    function renderMessages() {
        elements.messages.innerHTML = '';
        for (const msg of state.messages) {
            elements.messages.appendChild(createMessageElement(msg));
        }
        scrollToBottom();
    }

    function scrollToBottom() {
        elements.messages.scrollTop = elements.messages.scrollHeight;
    }

    function addMessage(msg, isPending = false) {
        const el = createMessageElement(msg, isPending);
        elements.messages.appendChild(el);
        scrollToBottom();
        return el;
    }

    function removeMessage(id) {
        const el = elements.messages.querySelector(`[data-id="${id}"]`);
        if (el) el.remove();
    }

    function updateMessage(id, msg) {
        const el = elements.messages.querySelector(`[data-id="${id}"]`);
        if (el) {
            const newEl = createMessageElement(msg);
            el.replaceWith(newEl);
        }
    }

    function showEmptyState() {
        elements.emptyState.hidden = false;
        elements.chatArea.hidden = true;
        elements.composer.querySelector('.composer-inner').style.display = 'none';
        setGreeting();
    }

    function showChatArea() {
        elements.emptyState.hidden = true;
        elements.chatArea.hidden = false;
        elements.composer.querySelector('.composer-inner').style.display = 'flex';
    }

    async function loadConversations() {
        if (!state.user) return;
        try {
            const data = await apiRequest('/api/conversations');
            state.conversations = data.conversations || [];
            renderConversations();
        } catch (err) {
            showToast('Failed to load conversations', 'error');
        }
    }

    async function selectConversation(id) {
        state.activeConversationId = id;
        localStorage.setItem(STORAGE_KEYS.ACTIVE_CONVERSATION, id);
        const conv = state.conversations.find(c => c.id === id);
        if (!conv) return;

        showChatArea();
        try {
            const data = await apiRequest(`/api/conversations/${id}/messages`);
            state.messages = data.messages || [];
            renderMessages();
        } catch (err) {
            showToast('Failed to load messages', 'error');
            state.messages = [];
            renderMessages();
        }
        renderConversations();
        updateSendButton();
        if (window.innerWidth < 768) closeSidebar();
    }

    async function createConversation() {
        if (!state.user) {
            const conv = {
                id: 'local_' + crypto.randomUUID(),
                title: 'New chat',
                is_pinned: false,
                updated_at: new Date().toISOString(),
                created_at: new Date().toISOString(),
                messages: []
            };
            state.conversations.unshift(conv);
            saveGuestState();
            selectConversation(conv.id);
            return conv;
        }

        try {
            const data = await apiRequest('/api/conversations', { method: 'POST' });
            const conv = data.conversation;
            state.conversations.unshift(conv);
            selectConversation(conv.id);
            return conv;
        } catch (err) {
            showToast('Failed to create conversation', 'error');
        }
    }

    async function renameConversation(id, title) {
        if (!state.user) {
            const conv = state.conversations.find(c => c.id === id);
            if (conv) {
                conv.title = title;
                saveGuestState();
                renderConversations();
            }
            return;
        }
        try {
            await apiRequest(`/api/conversations/${id}`, {
                method: 'PATCH',
                body: { title }
            });
            const conv = state.conversations.find(c => c.id === id);
            if (conv) conv.title = title;
            renderConversations();
        } catch (err) {
            showToast('Failed to rename conversation', 'error');
        }
    }

    async function togglePinConversation(id) {
        const conv = state.conversations.find(c => c.id === id);
        if (!conv) return;
        const newPinned = !conv.is_pinned;

        if (!state.user) {
            conv.is_pinned = newPinned;
            saveGuestState();
            renderConversations();
            return;
        }
        try {
            await apiRequest(`/api/conversations/${id}`, {
                method: 'PATCH',
                body: { is_pinned: newPinned }
            });
            conv.is_pinned = newPinned;
            renderConversations();
        } catch (err) {
            showToast('Failed to update conversation', 'error');
        }
    }

    async function deleteConversation(id) {
        const conv = state.conversations.find(c => c.id === id);
        if (!conv) return;

        if (!state.user) {
            state.conversations = state.conversations.filter(c => c.id !== id);
            if (state.activeConversationId === id) {
                state.activeConversationId = null;
                localStorage.removeItem(STORAGE_KEYS.ACTIVE_CONVERSATION);
                showEmptyState();
                state.messages = [];
                renderMessages();
            }
            saveGuestState();
            renderConversations();
            return;
        }
        try {
            await apiRequest(`/api/conversations/${id}`, { method: 'DELETE' });
            state.conversations = state.conversations.filter(c => c.id !== id);
            if (state.activeConversationId === id) {
                state.activeConversationId = null;
                localStorage.removeItem(STORAGE_KEYS.ACTIVE_CONVERSATION);
                showEmptyState();
                state.messages = [];
                renderMessages();
            }
            renderConversations();
        } catch (err) {
            showToast('Failed to delete conversation', 'error');
        }
    }

    function updateSendButton() {
        const hasText = elements.messageInput.value.trim().length > 0;
        const hasAttachment = !!state.attachment;
        elements.sendBtn.disabled = !(hasText || hasAttachment) || state.isSending;
    }

    function setAttachment(file) {
        if (!file) {
            state.attachment = null;
            elements.attachmentPreview.hidden = true;
            elements.attachmentName.textContent = '';
            elements.attachBtn.disabled = !state.user;
            updateSendButton();
            return;
        }
        if (file.size > 5 * 1024 * 1024) {
            showToast('Image must be 5MB or smaller', 'error');
            return;
        }
        const validTypes = ['image/jpeg', 'image/png', 'image/webp'];
        if (!validTypes.includes(file.type)) {
            showToast('Only JPEG, PNG, and WebP images are supported', 'error');
            return;
        }
        state.attachment = file;
        elements.attachmentName.textContent = file.name;
        elements.attachmentPreview.hidden = false;
        updateSendButton();
    }

    function clearAttachment() {
        setAttachment(null);
    }

    function saveDraft() {
        if (state.activeConversationId) {
            const draft = {
                text: elements.messageInput.value,
                attachment: state.attachment ? state.attachment.name : null
            };
            localStorage.setItem(STORAGE_KEYS.DRAFT + state.activeConversationId, JSON.stringify(draft));
        }
    }

    function loadDraft() {
        if (state.activeConversationId) {
            const saved = localStorage.getItem(STORAGE_KEYS.DRAFT + state.activeConversationId);
            if (saved) {
                try {
                    const draft = JSON.parse(saved);
                    elements.messageInput.value = draft.text || '';
                    return draft;
                } catch {}
            }
        }
        return null;
    }

    function clearDraft() {
        if (state.activeConversationId) {
            localStorage.removeItem(STORAGE_KEYS.DRAFT + state.activeConversationId);
        }
    }

    async function sendMessage() {
        if (state.isSending) return;
        const text = elements.messageInput.value.trim();
        const hasAttachment = !!state.attachment;
        if (!text && !hasAttachment) return;

        state.isSending = true;
        elements.sendBtn.disabled = true;
        elements.messageInput.disabled = true;
        elements.attachBtn.disabled = true;

        const draft = { text: elements.messageInput.value, attachment: state.attachment };
        elements.messageInput.value = '';
        elements.messageInput.style.height = 'auto';
        clearAttachment();
        updateSendButton();

        const tempId = 'temp_' + crypto.randomUUID();
        const userMsg = {
            id: tempId,
            role: 'user',
            content: text,
            created_at: new Date().toISOString(),
            attachment_name: draft.attachment?.name || null
        };
        addMessage(userMsg, true);

        try {
            const formData = new FormData();
            if (text) formData.append('text', text);
            if (state.attachment) formData.append('image', state.attachment);
            if (state.activeConversationId && !state.activeConversationId.startsWith('local_')) {
                formData.append('conversation_id', state.activeConversationId);
            }

            const headers = {};
            const token = state.user?.token || state.guest?.token;
            if (token) headers['Authorization'] = `Bearer ${token}`;

            const response = await fetch(`${API_BASE}/api/chat`, { method: 'POST', headers, body: formData });
            const data = await response.json().catch(() => ({}));

            if (!response.ok) throw new Error(data.error || `HTTP ${response.status}`);

            removeMessage(tempId);
            clearDraft();

            if (data.conversation_id && (!state.activeConversationId || state.activeConversationId.startsWith('local_'))) {
                state.activeConversationId = data.conversation_id;
                localStorage.setItem(STORAGE_KEYS.ACTIVE_CONVERSATION, data.conversation_id);
            }

            const assistantMsg = {
                id: crypto.randomUUID(),
                role: 'assistant',
                content: data.response,
                created_at: new Date().toISOString()
            };
            addMessage(assistantMsg);

            if (state.user) {
                await loadConversations();
            } else {
                state.conversations[0].messages.push(userMsg, assistantMsg);
                state.conversations[0].updated_at = new Date().toISOString();
                if (state.conversations[0].title === 'New chat') {
                    state.conversations[0].title = text.slice(0, 50) || (draft.attachment ? 'Image chat' : 'New chat');
                }
                saveGuestState();
                renderConversations();
            }
        } catch (err) {
            removeMessage(tempId);
            elements.messageInput.value = draft.text;
            if (draft.attachment) setAttachment(new File([draft.attachment], draft.attachment.name, { type: draft.attachment.type }));
            showToast(err.message || 'Failed to send message', 'error');
        } finally {
            state.isSending = false;
            elements.messageInput.disabled = false;
            elements.attachBtn.disabled = !state.user;
            elements.messageInput.focus();
            updateSendButton();
        }
    }

    function showToast(message, type = 'info', title = '') {
        const toast = document.createElement('div');
        toast.className = `toast ${type}`;
        const icons = {
            success: '<svg class="icon toast-icon" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><path d="M22 11.08V12a10 10 0 1 1-5.93-9.14"/><polyline points="22 4 12 14.01 9 11.01"/></svg>',
            error: '<svg class="icon toast-icon" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><circle cx="12" cy="12" r="10"/><path d="M15 9l-6 6M9 9l6 6"/></svg>',
            info: '<svg class="icon toast-icon" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><circle cx="12" cy="12" r="10"/><path d="M12 16v-4M12 8h.01"/></svg>'
        };
        toast.innerHTML = `
            ${icons[type] || icons.info}
            <div class="toast-content">
                ${title ? `<div class="toast-title">${escapeHtml(title)}</div>` : ''}
                <div class="toast-message">${escapeHtml(message)}</div>
            </div>
            <button class="toast-close" aria-label="Dismiss"><svg class="icon" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><path d="M18 6L6 18M6 6l12 12"/></svg></button>
        `;
        toast.querySelector('.toast-close').addEventListener('click', () => dismissToast(toast));
        elements.toastContainer.appendChild(toast);
        setTimeout(() => dismissToast(toast), 4000);
    }

    function dismissToast(toast) {
        toast.classList.add('removing');
        setTimeout(() => toast.remove(), 200);
    }

    function openModal(modal) {
        modal.hidden = false;
        document.body.style.overflow = 'hidden';
        const focusable = modal.querySelector('input, button, select, textarea');
        if (focusable) focusable.focus();
    }

    function closeModal(modal) {
        modal.hidden = true;
        document.body.style.overflow = '';
    }

    function closeAllModals() {
        document.querySelectorAll('.modal-overlay').forEach(m => closeModal(m));
    }

    function showAuthModal(mode = 'login') {
        const isLogin = mode === 'login';
        elements.authForm.reset();
        document.querySelectorAll('#authForm .field-error').forEach(e => e.textContent = '');
        elements.authTitle.textContent = isLogin ? 'Sign in to Cortexa' : 'Create account';
        elements.authSubtitle.textContent = isLogin ? 'Enter your credentials to continue' : 'Enter your details to create an account';
        elements.authSubmit.textContent = isLogin ? 'Sign in' : 'Create account';
        elements.switchText.textContent = isLogin ? "Don't have an account?" : 'Already have an account?';
        elements.switchMode.textContent = isLogin ? 'Create one' : 'Sign in';
        elements.usernameField.hidden = isLogin;
        elements.confirmField.hidden = isLogin;
        elements.authEmail.required = true;
        elements.authUsername.required = !isLogin;
        elements.authConfirm.required = !isLogin;
        openModal(elements.authModal);
    }

    function showSettingsModal(tab = 'account') {
        if (!state.user) return;
        elements.profileForm.reset();
        elements.passwordForm.reset();
        elements.deleteForm.reset();
        document.querySelectorAll('#settingsModal .field-error').forEach(e => e.textContent = '');
        elements.profileEmail.value = state.user.email || '';
        elements.profileUsername.value = state.user.username || '';
        elements.themeSelect.value = state.theme;
        switchTab(tab);
        openModal(elements.settingsModal);
    }

    function switchTab(tab) {
        elements.tabBtns.forEach(btn => {
            const active = btn.dataset.tab === tab;
            btn.classList.toggle('active', active);
            btn.setAttribute('aria-selected', active);
        });
        elements.tabPanels.forEach(panel => {
            panel.hidden = panel.id !== `${tab}Panel`;
        });
    }

    async function handleAuthSubmit(e) {
        e.preventDefault();
        const isLogin = elements.authSubmit.textContent === 'Sign in';
        const email = elements.authEmail.value.trim();
        const username = elements.authUsername.value.trim();
        const password = elements.authPassword.value;
        const confirm = elements.authConfirm.value;

        document.querySelectorAll('#authForm .field-error').forEach(el => el.textContent = '');

        if (!email || !email.includes('@')) {
            elements.emailError.textContent = 'A valid email is required';
            return;
        }
        if (!isLogin && (username.length < 2 || username.length > 40)) {
            elements.usernameError.textContent = 'Username must be 2-40 characters';
            return;
        }
        if (password.length < 8) {
            elements.passwordError.textContent = 'Password must be at least 8 characters';
            return;
        }
        if (!isLogin && password !== confirm) {
            elements.confirmError.textContent = 'Passwords do not match';
            return;
        }

        elements.authSubmit.disabled = true;
        elements.authSubmit.textContent = isLogin ? 'Signing in...' : 'Creating account...';

        try {
            let payload, endpoint;
            if (isLogin) {
                endpoint = '/api/auth/login';
                payload = { email, password };
            } else {
                endpoint = '/api/auth/register';
                payload = {
                    email,
                    username,
                    password,
                    guest_id: state.guest?.guest_id,
                    messages: state.guest ? state.conversations.flatMap(c => c.messages || []) : undefined
                };
            }
            const data = await apiRequest(endpoint, { method: 'POST', body: payload });

            state.user = { token: data.token, user_id: data.user_id, username: data.username, is_premium: data.is_premium };
            state.guest = null;
            saveUserState();
            clearGuestState();
            closeModal(elements.authModal);
            updateAuthUI();
            await loadConversations();
            const savedActive = localStorage.getItem(STORAGE_KEYS.ACTIVE_CONVERSATION);
            if (savedActive) {
                const conv = state.conversations.find(c => c.id === savedActive);
                if (conv) selectConversation(conv.id);
            } else if (state.conversations.length > 0) {
                selectConversation(state.conversations[0].id);
            } else {
                showEmptyState();
            }
            showToast(isLogin ? 'Welcome back!' : 'Account created successfully', 'success');
        } catch (err) {
            if (err.status === 409) {
                elements.emailError.textContent = 'Email or username already registered';
            } else if (err.status === 400) {
                elements.passwordError.textContent = err.message || 'Invalid input';
            } else {
                showToast(err.message || 'Authentication failed', 'error');
            }
        } finally {
            elements.authSubmit.disabled = false;
            elements.authSubmit.textContent = isLogin ? 'Sign in' : 'Create account';
        }
    }

    async function handleProfileSubmit(e) {
        e.preventDefault();
        const email = elements.profileEmail.value.trim();
        const username = elements.profileUsername.value.trim();
        const currentPassword = elements.profileCurrentPassword.value;

        document.querySelectorAll('#profileForm .field-error').forEach(el => el.textContent = '');

        if (!email || !email.includes('@')) {
            elements.profileEmailError.textContent = 'A valid email is required';
            return;
        }
        if (username.length < 2 || username.length > 40) {
            elements.profileUsernameError.textContent = 'Username must be 2-40 characters';
            return;
        }
        if (!currentPassword) {
            elements.profileCurrentPasswordError.textContent = 'Current password is required';
            return;
        }
        if (email === state.user.email && username === state.user.username) {
            showToast('No changes made', 'info');
            return;
        }

        const submitBtn = elements.profileForm.querySelector('button[type="submit"]');
        submitBtn.disabled = true;
        submitBtn.textContent = 'Saving...';

        try {
            const data = await apiRequest('/api/user/profile', {
                method: 'PATCH',
                body: { email, username, current_password: currentPassword }
            });
            state.user = { ...state.user, token: data.token, username: data.username, email: data.email };
            saveUserState();
            updateAuthUI();
            elements.profileCurrentPassword.value = '';
            showToast('Profile updated', 'success');
        } catch (err) {
            if (err.status === 409) elements.profileEmailError.textContent = 'Email or username already in use';
            else if (err.status === 401) elements.profileCurrentPasswordError.textContent = 'Incorrect password';
            else showToast(err.message || 'Failed to update profile', 'error');
        } finally {
            submitBtn.disabled = false;
            submitBtn.textContent = 'Save changes';
        }
    }

    async function handlePasswordSubmit(e) {
        e.preventDefault();
        const current = elements.passwordCurrent.value;
        const newPass = elements.passwordNew.value;
        const confirm = elements.passwordConfirm.value;

        document.querySelectorAll('#passwordForm .field-error').forEach(el => el.textContent = '');

        if (!current) {
            elements.passwordCurrentError.textContent = 'Current password is required';
            return;
        }
        if (newPass.length < 8) {
            elements.passwordNewError.textContent = 'Password must be at least 8 characters';
            return;
        }
        if (newPass !== confirm) {
            elements.passwordConfirmError.textContent = 'Passwords do not match';
            return;
        }

        const submitBtn = elements.passwordForm.querySelector('button[type="submit"]');
        submitBtn.disabled = true;
        submitBtn.textContent = 'Updating...';

        try {
            const data = await apiRequest('/api/user/password', {
                method: 'POST',
                body: { current_password: current, new_password: newPass, confirm_password: confirm }
            });
            state.user = { ...state.user, token: data.token };
            saveUserState();
            elements.passwordForm.reset();
            showToast('Password updated', 'success');
        } catch (err) {
            if (err.status === 401) elements.passwordCurrentError.textContent = 'Incorrect password';
            else if (err.status === 400) elements.passwordNewError.textContent = err.message;
            else showToast(err.message || 'Failed to update password', 'error');
        } finally {
            submitBtn.disabled = false;
            submitBtn.textContent = 'Update password';
        }
    }

    async function handleDeleteAccount(e) {
        e.preventDefault();
        const confirmText = elements.deleteConfirm.value.trim();
        const password = elements.deletePassword.value;

        elements.deleteConfirmError.textContent = '';
        elements.deletePasswordError.textContent = '';

        if (confirmText !== 'DELETE') {
            elements.deleteConfirmError.textContent = 'Type DELETE to confirm';
            return;
        }
        if (!password) {
            elements.deletePasswordError.textContent = 'Password is required';
            return;
        }

        const submitBtn = elements.deleteForm.querySelector('button[type="submit"]');
        submitBtn.disabled = true;
        submitBtn.textContent = 'Deleting...';

        try {
            await apiRequest('/api/user/account', {
                method: 'DELETE',
                body: { password, confirm: 'DELETE' }
            });
            clearUserState();
            closeModal(elements.settingsModal);
            await initGuest();
            updateAuthUI();
            showEmptyState();
            showToast('Account deleted', 'success');
        } catch (err) {
            if (err.status === 401) elements.deletePasswordError.textContent = 'Incorrect password';
            else showToast(err.message || 'Failed to delete account', 'error');
        } finally {
            submitBtn.disabled = false;
            submitBtn.textContent = 'Delete account';
        }
    }

    function handleThemeChange() {
        applyTheme(elements.themeSelect.value);
    }

    function handleRenameSubmit(e) {
        e.preventDefault();
        const title = elements.renameInput.value.trim();
        if (!title) return;
        const convId = elements.renameModal.dataset.convId;
        if (convId) {
            renameConversation(convId, title);
            closeModal(elements.renameModal);
        }
    }

    function confirmDeleteConversation() {
        const convId = elements.deleteConfirmModal.dataset.convId;
        if (convId) {
            deleteConversation(convId);
            closeModal(elements.deleteConfirmModal);
        }
    }

    function setupEventListeners() {
        elements.sidebarToggle.addEventListener('click', () => {
            if (window.innerWidth < 768) {
                state.sidebarOpen = !state.sidebarOpen;
                elements.sidebar.classList.toggle('open', state.sidebarOpen);
                saveSidebarState();
            } else {
                state.sidebarCollapsed = !state.sidebarCollapsed;
                elements.sidebar.classList.toggle('collapsed', state.sidebarCollapsed);
                saveSidebarState();
            }
        });

        elements.newChatBtn.addEventListener('click', createConversation);

        elements.conversationSearch.addEventListener('input', renderConversations);

        elements.conversationList.addEventListener('click', e => {
            const item = e.target.closest('.conversation-item');
            if (!item) return;
            const id = item.dataset.id;
            if (e.target.closest('.rename-btn')) {
                e.stopPropagation();
                openRenameModal(id);
            } else if (e.target.closest('.pin-btn')) {
                e.stopPropagation();
                togglePinConversation(id);
            } else if (e.target.closest('.delete-btn')) {
                e.stopPropagation();
                openDeleteConfirmModal(id);
            } else {
                selectConversation(id);
            }
        });

        elements.conversationList.addEventListener('keydown', e => {
            if (e.key === 'Enter' || e.key === ' ') {
                const item = e.target.closest('.conversation-item');
                if (item) {
                    e.preventDefault();
                    selectConversation(item.dataset.id);
                }
            }
        });

        elements.accountBtn.addEventListener('click', () => {
            const expanded = elements.accountBtn.getAttribute('aria-expanded') === 'true';
            elements.accountBtn.setAttribute('aria-expanded', !expanded);
            elements.accountMenu.hidden = expanded;
        });

        document.addEventListener('click', e => {
            if (!elements.accountBtn.contains(e.target) && !elements.accountMenu.contains(e.target)) {
                elements.accountBtn.setAttribute('aria-expanded', 'false');
                elements.accountMenu.hidden = true;
            }
        });

        elements.signInBtn.addEventListener('click', () => {
            closeModal(elements.accountMenu);
            showAuthModal('login');
        });

        elements.settingsBtn.addEventListener('click', () => {
            closeModal(elements.accountMenu);
            showSettingsModal('account');
        });

        elements.signOutBtn.addEventListener('click', async () => {
            closeModal(elements.accountMenu);
            clearUserState();
            await initGuest();
            updateAuthUI();
            showEmptyState();
            showToast('Signed out', 'info');
        });

        elements.authClose.addEventListener('click', () => closeModal(elements.authModal));
        elements.authModal.addEventListener('click', e => { if (e.target === elements.authModal) closeModal(elements.authModal); });
        elements.authForm.addEventListener('submit', handleAuthSubmit);
        elements.switchMode.addEventListener('click', () => {
            const isLogin = elements.authSubmit.textContent === 'Sign in';
            showAuthModal(isLogin ? 'register' : 'login');
        });

        elements.settingsClose.addEventListener('click', () => closeModal(elements.settingsModal));
        elements.settingsModal.addEventListener('click', e => { if (e.target === elements.settingsModal) closeModal(elements.settingsModal); });
        elements.tabBtns.forEach(btn => btn.addEventListener('click', () => switchTab(btn.dataset.tab)));
        elements.profileForm.addEventListener('submit', handleProfileSubmit);
        elements.passwordForm.addEventListener('submit', handlePasswordSubmit);
        elements.deleteForm.addEventListener('submit', handleDeleteAccount);
        elements.themeSelect.addEventListener('change', handleThemeChange);

        elements.renameCancel.addEventListener('click', () => closeModal(elements.renameModal));
        elements.renameForm.addEventListener('submit', handleRenameSubmit);
        elements.renameModal.addEventListener('click', e => { if (e.target === elements.renameModal) closeModal(elements.renameModal); });

        elements.deleteConvCancel.addEventListener('click', () => closeModal(elements.deleteConfirmModal));
        elements.deleteConvConfirm.addEventListener('click', confirmDeleteConversation);
        elements.deleteConfirmModal.addEventListener('click', e => { if (e.target === elements.deleteConfirmModal) closeModal(elements.deleteConfirmModal); });

        elements.messageInput.addEventListener('input', () => {
            elements.messageInput.style.height = 'auto';
            elements.messageInput.style.height = Math.min(elements.messageInput.scrollHeight, 180) + 'px';
            updateSendButton();
            saveDraft();
        });

        elements.messageInput.addEventListener('keydown', e => {
            if (e.key === 'Enter' && !e.shiftKey) {
                e.preventDefault();
                sendMessage();
            }
        });

        elements.sendBtn.addEventListener('click', e => {
            e.preventDefault();
            sendMessage();
        });

        elements.composer.addEventListener('submit', e => {
            e.preventDefault();
            sendMessage();
        });

        elements.attachBtn.addEventListener('click', () => {
            if (!state.user) {
                showToast('Sign in to attach images', 'error');
                return;
            }
            const input = document.createElement('input');
            input.type = 'file';
            input.accept = 'image/jpeg,image/png,image/webp';
            input.onchange = e => {
                const file = e.target.files[0];
                if (file) setAttachment(file);
            };
            input.click();
        });

        elements.attachmentRemove.addEventListener('click', clearAttachment);

        document.addEventListener('keydown', e => {
            if (e.key === 'Escape') closeAllModals();
        });

        window.matchMedia('(prefers-color-scheme: dark)').addEventListener('change', e => {
            if (!localStorage.getItem(STORAGE_KEYS.THEME)) {
                applyTheme(e.matches ? 'dark' : 'light');
                elements.themeSelect.value = e.matches ? 'dark' : 'light';
            }
        });
    }

    function openRenameModal(id) {
        const conv = state.conversations.find(c => c.id === id);
        if (!conv) return;
        elements.renameModal.dataset.convId = id;
        elements.renameInput.value = conv.title;
        document.getElementById('renameError').textContent = '';
        openModal(elements.renameModal);
        elements.renameInput.focus();
        elements.renameInput.select();
    }

    function openDeleteConfirmModal(id) {
        elements.deleteConfirmModal.dataset.convId = id;
        openModal(elements.deleteConfirmModal);
    }

    function closeSidebar() {
        if (window.innerWidth < 768) {
            state.sidebarOpen = false;
            elements.sidebar.classList.remove('open');
            saveSidebarState();
        }
    }

    async function init() {
        initElements();
        state.deviceId = generateDeviceId();
        applyTheme(getTheme());
        loadSidebarState();
        loadUserState();
        await initGuest();
        updateAuthUI();
        setupEventListeners();

        if (state.user) {
            await loadConversations();
            const savedActive = localStorage.getItem(STORAGE_KEYS.ACTIVE_CONVERSATION);
            if (savedActive) {
                const conv = state.conversations.find(c => c.id === savedActive);
                if (conv) selectConversation(conv.id);
            } else if (state.conversations.length > 0) {
                selectConversation(state.conversations[0].id);
            } else {
                showEmptyState();
            }
        } else {
            showEmptyState();
        }

        elements.messageInput.focus();
    }

    if (document.readyState === 'loading') {
        document.addEventListener('DOMContentLoaded', init);
    } else {
        init();
    }
})();